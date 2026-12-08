# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the tables, records and build events that the readers of this
package's sweeps wrote of one build's event file (check.sh) to how
proposals/done/bazel_sweeps.md ("The table") and proposals/done/pdk_packages.md
("Acceptance") attribute each failure:
- each report's into its own column, the variant's other columns standing;
- a shared pool's, whose solve program fails a session that ngspice can't
  solve, into each report that waited on it, in the solve program's words;
- a pool's compile action's, whose simulation fails to compile, into the
  report that waited on it, in the compile program's words, the variant's
  other columns standing;
- a variant's own target's once, as its error;
- each sweep's variants alone, whatever another's names;
- Case 1 (run_fails): one failing run action of signoff_reports fails the
  entries of that run's keys alone (both drc and antenna), leaving every other
  entry's report intact;
- Case 2 (misconfigured): one misconfigured check found by signoff_reports
  (LedareSignoffFault) fails that run's entry alone with the rule's message,
  leaving every other report of the variant intact;
- Case 3 (pdk_fails): a sweep whose PDK-derived file failed to build still
  renders the table of its entries, its keys named by themselves;
- Case 4 (status_sweep/ok): an entry of an unlisted key or an unimplemented
  key records its status, not a report;
- Case 5 (status_sweep/own_fails): a variant whose own target fails before any
  report builds, while its status entries build, records one failure of the
  whole variant, not one of each check.
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass, field
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare.spec import spec_report_pb2
from ledare.sweep import sweep_pb2

_PACKAGE = "//framework_tests/private/sweeps/attribution/fixture"
_FIXTURE_DIR = "framework_tests/private/sweeps/attribution/fixture"
_LVS = "netgen stopped: a stand-in for an LVS action that fails"
_DRC = "magic stopped: a stand-in for a DRC action that fails"
_SIGNOFF = "signoff stopped: a stand-in for a sign-off action that fails"
_ANALYSIS = "a stand-in for an LVS report whose analysis fails"
# The solve program's words of the session whose operating point ngspice
# can't solve, which fail the shared pool's reports.
_STAGE = "ngspice didn't complete an analysis that it ran"
_POST_STAGE = "ngspice stopped: a stand-in for a solver stage after layout"
# The compile program's words of the simulation that it refuses, of a net
# named `all`.
_COMPILE = "net 'all': ngspice can't save a net of that name"
_OWN = "a stand-in for a variant's own target whose analysis fails"
_PARTIAL = (
    "merge stopped: a stand-in for an own target of the variant whose action fails"
)
_FAILING_DRC_RUN = "magic stopped: failing DRC run action for both drc and antenna"
_FAULT_RULE_MESSAGE = "it reserves 768 MB, where an action reserves 512 or 1024"
_HVW_REASON = "no high-voltage well rule on this fixture PDK"

# Every sign-off key tabulated by a sweep with layout (`_SWEPT_KEYS` in
# ledare/ledare.bzl), in alphabetical order.
_SWEPT_KEYS = (
    "antenna",
    "butted_taps",
    "contact_coverage",
    "device_sizes",
    "diode_bias",
    "drc",
    "electromigration",
    "guard_rings",
    "high_voltage_wells",
    "hot_carriers",
    "matched_cuts",
    "mos_capacitor_area",
    "narrow_poly",
    "poly_currents",
    "preferred_resistor_currents",
    "redundant_cuts",
    "resistor_currents",
    "routing_over_resistors",
    "source_tap_distance",
    "speed_critical_fanout",
    "tap_contacts",
    "tap_distance",
    "u_shaped_diffusion",
    "voltages",
    "well_bias",
)


class Checks:
    """What failed of the checks, each said once."""

    def __init__(self) -> None:
        self.failed: list[str] = []

    def that(self, held: bool, what: str) -> None:
        print(("ok   " if held else "FAIL ") + what)
        if not held:
            self.failed.append(what)


@dataclass
class EntryOutcome:
    """What the build event stream recorded for one top-level entry target."""

    success: bool = False
    aborted: bool = False
    files: list[str] = field(default_factory=list)


def _canonical(label: str) -> str:
    if label.startswith("@@//"):
        return label[2:]
    return label


def _read_events(path: Path) -> dict[str, EntryOutcome]:
    """Reads per-target outcomes and default output file names from BEP JSON."""
    sets: dict[str, dict[str, object]] = {}
    raw_file_sets: dict[str, list[str]] = {}
    outcomes: dict[str, EntryOutcome] = {}
    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        event = json.loads(line)
        event_id = event.get("id", {})
        if not isinstance(event_id, dict):
            continue
        if "namedSet" in event_id:
            named_id = event_id["namedSet"].get("id", "")
            named = event.get("namedSetOfFiles", {})
            if isinstance(named_id, str) and isinstance(named, dict):
                sets[named_id] = named
        elif "targetConfigured" in event_id:
            target = event_id["targetConfigured"]
            if not isinstance(target, dict) or "aspect" in target:
                continue
            label = _canonical(str(target.get("label", "")))
            if "aborted" in event:
                entry = outcomes.setdefault(label, EntryOutcome())
                entry.aborted = True
                entry.success = False
        elif "targetCompleted" in event_id:
            target = event_id["targetCompleted"]
            if not isinstance(target, dict) or "aspect" in target:
                continue
            label = _canonical(str(target.get("label", "")))
            entry = outcomes.setdefault(label, EntryOutcome())
            if "aborted" in event:
                entry.aborted = True
                entry.success = False
                continue
            completed = event.get("completed", {})
            if not isinstance(completed, dict):
                continue
            entry.success = bool(completed.get("success", False))
            ids: list[str] = []
            for group in completed.get("outputGroup", []):
                if isinstance(group, dict) and group.get("name") == "default":
                    for fs in group.get("fileSets", []):
                        if isinstance(fs, dict) and isinstance(fs.get("id"), str):
                            ids.append(fs["id"])
            raw_file_sets[label] = ids

    def resolve(ids: list[str]) -> list[str]:
        found: list[str] = []
        seen: set[str] = set()
        pending = list(ids)
        while pending:
            current = pending.pop(0)
            if current in seen:
                continue
            seen.add(current)
            named = sets.get(current)
            if not named:
                continue
            files_list = named.get("files", [])
            if isinstance(files_list, list):
                for item in files_list:
                    if isinstance(item, dict) and isinstance(item.get("name"), str):
                        found.append(item["name"])
            nested = named.get("fileSets", [])
            if isinstance(nested, list):
                for item in nested:
                    if isinstance(item, dict) and isinstance(item.get("id"), str):
                        pending.append(item["id"])
        return found

    for label, ids in raw_file_sets.items():
        outcomes[label].files = resolve(ids)
    return outcomes


def _sweep_entries(
    outcomes: dict[str, EntryOutcome], sweep: str
) -> dict[str, EntryOutcome]:
    """Every entry target of `sweep` in this fixture package, by target name."""
    prefix = f"{_PACKAGE}:{sweep}"
    return {
        label.split(":", 1)[1]: outcome
        for label, outcome in outcomes.items()
        if label.startswith(prefix) and label.endswith("_entry")
    }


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


def _status_only(
    checks: Checks,
    message: Message,
    expected_pdk: str,
    expected_unchecked: str,
    what: str,
) -> None:
    """Holds a carried status message to holding only `pdk` and `unchecked`."""
    fields = [f.name for f, _ in message.ListFields()]
    pdk = getattr(message, "pdk")
    unchecked = getattr(message, "unchecked")
    checks.that(
        fields == ["pdk", "unchecked"]
        and pdk == expected_pdk
        and unchecked == expected_unchecked,
        f"{what} holds status alone ({fields}, {unchecked!r})",
    )


def _table_section(table: str) -> list[str]:
    """The table's header and variant rows, up to the first blank line."""
    rows: list[str] = []
    for line in table.splitlines():
        if not line.strip():
            break
        rows.append(line)
    return rows


def _check_error_labels(table: str) -> list[str]:
    """The `<variant>, <label>` prefixes listed under `Check errors:`."""
    lines = table.splitlines()
    try:
        start = lines.index("Check errors:") + 1
    except ValueError:
        return []
    labels: list[str] = []
    for line in lines[start:]:
        if not line.strip():
            break
        if line.startswith("  ") and ":" in line:
            labels.append(line[2:].split(":", 1)[0])
    return labels


def _assert_key_reports(
    checks: Checks,
    entries: dict[str, EntryOutcome],
    sweep: str,
    variant: str,
    expected_reports: dict[str, str],
    case_label: str,
) -> None:
    """Asserts that every unaffected sign-off key entry built and published
    both its own metadata `.txtpb` and its expected `.binpb` report in BEP."""
    for key, report_suffix in expected_reports.items():
        entry_name = f"{sweep}_{variant}+{key}_entry"
        outcome = entries.get(entry_name, EntryOutcome())
        expected_own = f"{_FIXTURE_DIR}/{entry_name}.txtpb"
        expected_report = f"{_FIXTURE_DIR}/{sweep}_{variant}_gf180mcuD_{report_suffix}"
        binpb_files = [f for f in outcome.files if f.endswith(".binpb")]
        checks.that(
            outcome.success
            and expected_own in outcome.files
            and binpb_files == [expected_report],
            f"{case_label}: {entry_name} published its own metadata and report {report_suffix} in BEP (files={outcome.files})",
        )


def check_attr(checks: Checks, directory: Path) -> None:
    record = _record(directory, "attr")
    table = (directory / "attr.txt").read_text()
    variant_names = [variant.name for variant in record.variants]
    variants = {variant.name: variant for variant in record.variants}
    checks.that(
        variant_names
        == [
            "analysis",
            "compile",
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
        "attr has its eleven variants, in its order",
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

    compiled = variants["compile"]
    checks.that(
        _COMPILE in _errors(compiled.schematic),
        "compile's compile action's words are its spec report's before layout",
    )
    checks.that(
        bool(compiled.extracted.expectations)
        and compiled.HasField("drc")
        and compiled.lvs.netlists_match,
        "compile's DRC, LVS and spec report after layout stand",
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
        variant_names = [variant.name for variant in record.variants]
        variants = {variant.name: variant for variant in record.variants}
        checks.that(variant_names == names, f"{sweep} has its own variants alone")
        bad = variants["bad"]
        checks.that(
            words in _errors(bad.schematic) and not bad.error,
            f"{sweep}'s bad's failure is its spec check's, not the variant's",
        )
    ok = _record(directory, "single").variants[1]
    checks.that(bool(ok.schematic.expectations), "single's ok stands")


def check_case1_run_fails(
    checks: Checks, directory: Path, outcomes: dict[str, EntryOutcome]
) -> None:
    """Case 1: one failing run action of signoff_reports fails the entries of
    that run's keys alone (both drc and antenna), leaving every other entry's
    report intact."""
    entries = _sweep_entries(outcomes, "run_fails")
    failed_entries = sorted(
        name for name, outcome in entries.items() if not outcome.success
    )
    checks.that(
        failed_entries == ["run_fails_v+antenna_entry", "run_fails_v+drc_entry"],
        f"Case 1: only drc and antenna entries failed in BEP: {failed_entries}",
    )
    _assert_key_reports(
        checks,
        entries,
        "run_fails",
        "v",
        {
            "tap_distance": "signoff_report.binpb",
            "well_bias": "signoff_report.binpb",
            "electromigration": "electromigration_report.binpb",
            "voltages": "voltages_report.binpb",
            "resistor_currents": "resistor_currents_report.binpb",
        },
        "Case 1",
    )

    record = _record(directory, "run_fails")
    table = (directory / "run_fails.txt").read_text()
    checks.that(not record.pdk_error, "Case 1: run_fails has no pdk_error")
    (v,) = record.variants
    checks.that(not v.error, "Case 1: variant has no whole-variant error")
    checks.that(
        list(v.check_errors) == ["drc"]
        and _FAILING_DRC_RUN in v.check_errors["drc"]
        and "LedareDrc" in v.check_errors["drc"],
        "Case 1: DRC failure recorded in check_errors['drc'] with failing action's message",
    )
    checks.that(
        not v.HasField("drc")
        and v.lvs.netlists_match
        and v.width_um > 0
        and bool(v.schematic.expectations)
        and bool(v.extracted.expectations)
        and v.HasField("signoff")
        and not v.signoff.errors
        and v.HasField("electromigration")
        and not v.electromigration.error
        and v.HasField("voltages")
        and not v.voltages.error
        and v.HasField("resistor_currents")
        and not v.resistor_currents.error,
        "Case 1: every other report of the variant stands intact",
    )
    row = next(line for line in table.splitlines() if line.startswith("v "))
    cells = row.split()
    checks.that(
        cells[2] == "error" and cells[3] == "ok" and "x" in cells[1],
        f"Case 1: table shows DRC error while size and LVS stand: {row}",
    )
    checks.that(
        f"  v, DRC: {_FAILING_DRC_RUN}" in table,
        "Case 1: table lists failing DRC run action's message under Check errors",
    )


def check_case2_misconfigured(
    checks: Checks, directory: Path, outcomes: dict[str, EntryOutcome]
) -> None:
    """Case 2: one misconfigured check found by signoff_reports
    (LedareSignoffFault) fails its own run's entry alone with the rule's
    message, leaving every other report intact."""
    entries = _sweep_entries(outcomes, "misconfigured")
    failed_entries = sorted(
        name for name, outcome in entries.items() if not outcome.success
    )
    checks.that(
        failed_entries == ["misconfigured_v+voltages_entry"],
        f"Case 2: only voltages entry failed in BEP: {failed_entries}",
    )
    _assert_key_reports(
        checks,
        entries,
        "misconfigured",
        "v",
        {
            "drc": "drc_report.binpb",
            "antenna": "drc_report.binpb",
            "tap_distance": "signoff_report.binpb",
            "well_bias": "signoff_report.binpb",
            "electromigration": "electromigration_report.binpb",
            "resistor_currents": "resistor_currents_report.binpb",
        },
        "Case 2",
    )

    record = _record(directory, "misconfigured")
    table = (directory / "misconfigured.txt").read_text()
    checks.that(not record.pdk_error, "Case 2: misconfigured has no pdk_error")
    (v,) = record.variants
    checks.that(
        not v.error and not v.check_errors, "Case 2: no variant or check_errors"
    )
    checks.that(
        "LedareSignoffFault" in v.voltages.error
        and _FAULT_RULE_MESSAGE in v.voltages.error,
        "Case 2: voltages.error carries LedareSignoffFault and the sign-off rule's message",
    )
    checks.that(
        v.HasField("drc")
        and v.drc.violations == 0
        and v.lvs.netlists_match
        and v.width_um > 0
        and bool(v.schematic.expectations)
        and bool(v.extracted.expectations)
        and v.HasField("signoff")
        and not v.signoff.errors
        and v.HasField("electromigration")
        and not v.electromigration.error
        and v.HasField("resistor_currents")
        and not v.resistor_currents.error,
        "Case 2: every other report of the variant stands intact",
    )
    row = next(line for line in table.splitlines() if line.startswith("v "))
    cells = row.split()
    # variant, size, DRC, LVS, sym, match, em, signoff, volts, ...
    checks.that(
        "x" in cells[1]
        and cells[2] == "0"
        and cells[3] == "ok"
        and cells[8] == "error"
        and cells[7] != "error",
        f"Case 2: table shows volts error with size, DRC, LVS and signoff intact: {row}",
    )


def check_case3_pdk_fails(
    checks: Checks, directory: Path, outcomes: dict[str, EntryOutcome]
) -> None:
    """Case 3: a sweep whose PDK-derived file failed to build still writes the
    table of its entries, its keys named by themselves."""
    entries = _sweep_entries(outcomes, "pdk_fails")
    pdk_entry = entries.get("pdk_fails_pdk_entry", EntryOutcome())
    checks.that(
        not pdk_entry.success and pdk_entry.aborted,
        "Case 3: pdk_fails_pdk_entry failed analysis in BEP",
    )

    record = _record(directory, "pdk_fails")
    table = (directory / "pdk_fails.txt").read_text()
    checks.that(
        "broken_pdk" in record.pdk_error and "electromigration" in record.pdk_error,
        "Case 3: record.pdk_error names the broken PDK and unlisted pool failure",
    )
    checks.that(
        [variant.name for variant in record.variants] == ["v"],
        "Case 3: pdk_fails has exactly one variant `v`",
    )
    (v,) = record.variants
    checks.that(
        not v.error,
        "Case 3: PDK analysis failure is not collapsed into variant.error",
    )
    expected_signoff_entries = sorted(
        [f"entry of {key}" for key in _SWEPT_KEYS] + ["entry of other runs"]
    )
    expected_record_errors = sorted(
        expected_signoff_entries + ["layout", "parameters", "symmetry"]
    )
    checks.that(
        sorted(v.check_errors) == expected_record_errors
        and all(
            "broken_pdk" in v.check_errors[key]
            and "electromigration" in v.check_errors[key]
            for key in expected_signoff_entries
        ),
        "Case 3: record.check_errors has the complete set of per-key entries (`entry of <key>`), with no guessed field",
    )
    table_rows = _table_section(table)
    checks.that(
        len(table_rows) == 2
        and table_rows[0].split()
        == [
            "variant",
            "size",
            "µm",
            "DRC",
            "LVS",
            "sym",
            "match",
            "em",
            "signoff",
            "volts",
            "spec",
        ],
        f"Case 3: table renders its header and single variant row (rows={len(table_rows)})",
    )
    checks.that(
        len(table_rows) == 2
        and table_rows[1].split()
        == [
            "v",
            "error",
            "-",
            "FAIL",
            "error",
            "error",
            "-",
            "-",
            "-",
            "error",
            "/",
            "error",
        ],
        f"Case 3: table renders v's row with expected columns ({table_rows[1] if len(table_rows) > 1 else '<missing>'})",
    )
    expected_table_errors = [
        f"v, {name}"
        for name in expected_signoff_entries + ["size µm", "parameters", "sym"]
    ]
    checks.that(
        _check_error_labels(table) == expected_table_errors,
        "Case 3: table lists the complete set of per-key diagnostics under Check errors",
    )
    checks.that(
        "PDK: the sweep's entry of its PDK failed to build" in table,
        "Case 3: table notes the PDK entry failure under it",
    )


def check_cases4_and_5_status_sweep(
    checks: Checks, directory: Path, outcomes: dict[str, EntryOutcome]
) -> None:
    """Case 4 (ok): unlisted and unimplemented keys record status, not a report.
    Case 5 (own_fails): own target fails before any report builds while status
    entries build -> one whole-variant failure, not one of each check."""
    entries = _sweep_entries(outcomes, "status_sweep")

    # Case 4 BEP checks: unlisted (`diode_bias`) and unimplemented
    # (`high_voltage_wells`) entries succeed and emit only their `.txtpb`
    # status file (no `.binpb` report).
    for key in ("diode_bias", "high_voltage_wells"):
        outcome = entries.get(f"status_sweep_ok+{key}_entry", EntryOutcome())
        report_files = [f for f in outcome.files if f.endswith(".binpb")]
        txtpb_files = [f for f in outcome.files if f.endswith(".txtpb")]
        checks.that(
            outcome.success and not report_files and len(txtpb_files) == 1,
            f"Case 4: status_sweep_ok+{key}_entry built status .txtpb only (files={outcome.files})",
        )

    # Case 5 BEP checks: status entries of `own_fails` (unlisted, unimplemented
    # and empty `_runs`) actually BUILT and SUCCEEDED while every report entry
    # failed waiting on the variant's own target.
    for key in ("diode_bias", "high_voltage_wells", "_runs"):
        outcome = entries.get(f"status_sweep_own_fails+{key}_entry", EntryOutcome())
        checks.that(
            outcome.success,
            f"Case 5: status entry status_sweep_own_fails+{key}_entry built",
        )
    for suffix in (
        "_schematic_entry",
        "_layout_entry",
        "_lvs_entry",
        "+drc_entry",
        "+voltages_entry",
    ):
        outcome = entries.get(f"status_sweep_own_fails{suffix}", EntryOutcome())
        checks.that(
            not outcome.success,
            f"Case 5: report entry status_sweep_own_fails{suffix} failed",
        )

    record = _record(directory, "status_sweep")
    table = (directory / "status_sweep.txt").read_text()
    variant_names = [variant.name for variant in record.variants]
    variants = {variant.name: variant for variant in record.variants}
    checks.that(
        variant_names == ["ok", "own_fails"],
        f"Case 5: status_sweep record has variants ['ok', 'own_fails'] once each (got {variant_names})",
    )

    # Case 4 record checks on `ok`.
    ok = variants["ok"]
    checks.that(not ok.error and not ok.check_errors, "Case 4: ok has no errors")
    checks.that(
        ok.HasField("drc")
        and ok.drc.violations == 0
        and ok.lvs.netlists_match
        and ok.HasField("signoff")
        and ok.HasField("voltages")
        and bool(ok.voltages.cell)
        and ok.HasField("electromigration")
        and bool(ok.electromigration.cell),
        "Case 4: ok's implemented checks carry real reports with cell set",
    )
    _status_only(
        checks,
        ok.diode_bias,
        "gf180mcuD",
        "gf180mcuD doesn't list it",
        "Case 4: unlisted diode_bias",
    )
    _status_only(
        checks,
        ok.high_voltage_wells,
        "gf180mcuD",
        f"gf180mcuD lists it as unimplemented: {_HVW_REASON}",
        "Case 4: unimplemented high_voltage_wells",
    )

    # Case 5 record and table checks on `own_fails`.
    own_fails = variants["own_fails"]
    own_target = f"{_PACKAGE}:status_sweep_values_own_fails_gf180mcuD"
    checks.that(
        f"{own_target}'s LedareValues failed:" in own_fails.error
        and own_fails.error.count(f"{own_target}'s LedareValues failed:") == 1,
        "Case 5: own_fails records its own target's failure once as variant.error",
    )
    checks.that(
        not any(
            own_fails.HasField(field_name)
            for field_name in (
                "schematic",
                "extracted",
                "drc",
                "lvs",
                "symmetry",
                "matching",
                "electromigration",
                "signoff",
                "voltages",
                "resistor_currents",
                "high_voltage_wells",
                "preferred_resistor_currents",
                "poly_currents",
                "narrow_poly",
                "hot_carriers",
                "diode_bias",
            )
        )
        and not own_fails.check_errors,
        "Case 5: own_fails has no report, no carried status, and no check_errors",
    )
    table_rows = _table_section(table)
    rendered_names = [row.split()[0] for row in table_rows[1:]]
    checks.that(
        rendered_names == ["ok", "own_fails"],
        f"Case 5: table renders exactly one ok row and one own_fails row (got {rendered_names})",
    )
    own_rows = [line for line in table.splitlines() if line.startswith("own_fails ")]
    checks.that(
        len(own_rows) == 1 and own_rows[0].split()[1] == "error:",
        f"Case 5: table shows own_fails once as a single whole-variant error row: {own_rows}",
    )
    checks.that(
        "  own_fails," not in table,
        "Case 5: own_fails has no per-check error lines under the table",
    )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--directory",
        required=True,
        help="where check.sh had the readers write `<sweep>.txt` and `.txtpb`",
    )
    parser.add_argument(
        "--events",
        required=True,
        help="the build event JSON file that check.sh wrote",
    )
    args = parser.parse_args(argv)
    directory = Path(args.directory)
    outcomes = _read_events(Path(args.events))
    checks = Checks()
    check_attr(checks, directory)
    check_single(checks, directory)
    check_case1_run_fails(checks, directory, outcomes)
    check_case2_misconfigured(checks, directory, outcomes)
    check_case3_pdk_fails(checks, directory, outcomes)
    check_cases4_and_5_status_sweep(checks, directory, outcomes)
    if checks.failed:
        print(f"\n{len(checks.failed)} failed")
        return 1
    print("\nevery failure attributed")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
