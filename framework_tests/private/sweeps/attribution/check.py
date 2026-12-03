# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the tables and records that the readers of this package's sweeps
wrote of one build's event file (check.sh) to how proposals/done/bazel_sweeps.md,
"The table", attributes each failure: each report's into its own column,
the variant's other columns standing; a shared stage's into each report that
waited on it; a variant's own target's once, as its error; and each sweep's
variants alone, whatever another's names."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from google.protobuf import text_format

from ledare.spec import spec_report_pb2
from ledare.sweep import sweep_pb2

_LVS = "netgen stopped: a stand-in for an LVS action that fails"
_DRC = "magic stopped: a stand-in for a DRC action that fails"
_SIGNOFF = "signoff stopped: a stand-in for a sign-off action that fails"
_ANALYSIS = "a stand-in for an LVS report whose analysis fails"
_STAGE = "ngspice stopped: a stand-in for a solver stage that two variants share"
_POST_STAGE = "ngspice stopped: a stand-in for a solver stage after layout"
_OWN = "a stand-in for a variant's own target whose analysis fails"
_PARTIAL = (
    "merge stopped: a stand-in for an own target of the variant whose action fails"
)


class Checks:
    """What failed of the checks, each said once."""

    def __init__(self) -> None:
        self.failed: list[str] = []

    def that(self, held: bool, what: str) -> None:
        print(("ok   " if held else "FAIL ") + what)
        if not held:
            self.failed.append(what)


def _errors(report: spec_report_pb2.SpecReport) -> str:
    """A spec report's errors' words, together."""
    return "\n".join(error.message for error in report.errors)


def _record(directory: Path, sweep: str) -> sweep_pb2.SweepReport:
    return text_format.Parse(
        (directory / f"{sweep}.txtpb").read_text(), sweep_pb2.SweepReport()
    )


def _laid_out(checks: Checks, variant: sweep_pb2.VariantReport) -> None:
    """That `variant`'s size and its spec reports before and after layout
    stand."""
    checks.that(variant.width_um > 0, f"{variant.name}'s size stands")
    checks.that(
        bool(variant.schematic.expectations) and not variant.schematic.errors,
        f"{variant.name}'s spec report before layout stands",
    )


def check_attr(checks: Checks, directory: Path) -> None:
    record = _record(directory, "attr")
    table = (directory / "attr.txt").read_text()
    variants = {variant.name: variant for variant in record.variants}
    checks.that(
        list(variants)
        == [
            "analysis",
            "drc",
            "lvs",
            "ok",
            "partial",
            "shared_a",
            "shared_b",
            "signoff",
            "two",
            "whole",
        ],
        "attr has its ten variants, in its order",
    )
    for name, variant in variants.items():
        if name != "whole":
            checks.that(not variant.error, f"{name} has no error of its own")

    ok = variants["ok"]
    _laid_out(checks, ok)
    checks.that(
        ok.HasField("drc") and ok.lvs.netlists_match and not ok.check_errors,
        "ok's DRC and LVS stand",
    )
    checks.that(
        bool(ok.extracted.expectations) and ok.HasField("signoff"),
        "ok's spec report after layout and its sign-off stand",
    )

    lvs = variants["lvs"]
    _laid_out(checks, lvs)
    checks.that(_LVS in lvs.lvs.result, "lvs's LVS action's words are its LVS report's")
    checks.that(lvs.HasField("drc") and not lvs.check_errors, "lvs's DRC stands")

    drc = variants["drc"]
    _laid_out(checks, drc)
    checks.that(
        list(drc.check_errors) == ["drc"] and _DRC in drc.check_errors["drc"],
        "drc's DRC action's words are its record's check error of DRC",
    )
    checks.that(
        not drc.HasField("drc") and drc.lvs.netlists_match,
        "drc's LVS stands, without a DRC report",
    )
    row = next(line for line in table.splitlines() if line.startswith("drc "))
    cells = row.split()
    checks.that(
        cells[2] == "error" and cells[3] == "ok" and "x" in cells[1],
        f"drc's row has `error` in DRC, and its size and LVS: {row}",
    )
    checks.that(
        f"  drc, DRC: {_DRC}" in table, "the table lists drc's DRC error under it"
    )

    signoff = variants["signoff"]
    _laid_out(checks, signoff)
    checks.that(
        any(_SIGNOFF in error.reason for error in signoff.signoff.errors),
        "signoff's sign-off action's words are its sign-off report's",
    )
    checks.that(
        signoff.HasField("drc") and signoff.lvs.netlists_match,
        "signoff's DRC and LVS stand",
    )

    analysis = variants["analysis"]
    _laid_out(checks, analysis)
    checks.that(
        _ANALYSIS in analysis.lvs.result,
        "analysis's LVS report's analysis is its LVS report's",
    )
    checks.that(analysis.HasField("drc"), "analysis's DRC stands")

    for name in ("shared_a", "shared_b"):
        shared = variants[name]
        checks.that(
            _STAGE in _errors(shared.schematic),
            f"{name}'s shared stage's words are its spec report's",
        )
        checks.that(
            bool(shared.extracted.expectations) and shared.HasField("drc"),
            f"{name}'s other checks stand",
        )

    two = variants["two"]
    checks.that(
        _STAGE in _errors(two.schematic) and _POST_STAGE not in _errors(two.schematic),
        "two's spec report before layout has its own stage's words alone",
    )
    checks.that(
        _POST_STAGE in _errors(two.extracted) and _STAGE not in _errors(two.extracted),
        "two's spec report after layout has its own stage's words alone",
    )

    # Its own target's action failed, which one report waited on, while its
    # other reports built: that report's failure, not the variant's.
    partial = variants["partial"]
    checks.that(
        _PARTIAL in _errors(partial.schematic),
        "partial's own target's failure is its spec report's, which waited on it",
    )
    checks.that(
        partial.width_um > 0
        and partial.HasField("drc")
        and partial.lvs.netlists_match
        and bool(partial.extracted.expectations),
        "partial's size, DRC, LVS and spec report after layout stand",
    )
    row = next(line for line in table.splitlines() if line.startswith("partial "))
    checks.that(
        not row.split()[1].startswith("error") and "error" in row.split()[9:],
        f"partial's row stands, its measurements' failed half `error`: {row}",
    )

    whole = variants["whole"]
    checks.that(
        whole.error.count(_OWN) == 1, "whole's own target's failure is its error, once"
    )
    checks.that(
        not any(
            whole.HasField(field)
            for field in ("schematic", "extracted", "drc", "lvs", "signoff")
        )
        and not whole.check_errors,
        "whole's failure is in no column",
    )


def check_single(checks: Checks, directory: Path) -> None:
    for sweep, names, words in (
        ("single", ["bad", "ok"], "a stand-in for the failing spec check of single"),
        (
            "single_other",
            ["bad"],
            "a stand-in for the failing spec check of single_other",
        ),
    ):
        record = _record(directory, sweep)
        variants = {variant.name: variant for variant in record.variants}
        checks.that(list(variants) == names, f"{sweep} has its own variants alone")
        bad = variants["bad"]
        checks.that(
            words in _errors(bad.schematic) and not bad.error,
            f"{sweep}'s bad's failure is its spec check's, not the variant's",
        )
    ok = _record(directory, "single").variants[1]
    checks.that(bool(ok.schematic.expectations), "single's ok stands")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--directory",
        required=True,
        help="where check.sh had the readers write `<sweep>.txt` and `.txtpb`",
    )
    args = parser.parse_args(argv)
    directory = Path(args.directory)
    checks = Checks()
    check_attr(checks, directory)
    check_single(checks, directory)
    if checks.failed:
        print(f"\n{len(checks.failed)} failed")
        return 1
    print("\nevery failure attributed")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
