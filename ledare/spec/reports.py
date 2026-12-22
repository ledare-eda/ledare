# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a spec check's report holds beside its measurements and errors: the
summary of each expectation, and the names of the errors that are the
check's own rather than a spec method's; and a report's text, as the
runner writes it.

The spec test merges and summarizes reports with it (ledare/spec/reading.py),
as the sign-off table does in Rust (ledare/signoff/table); it imports nothing of
how reports are read, so that a report's library carries no reader's
code.
A report's summaries and its text are the expectation core's, in Rust
(ledare/spec/summaries.rs, text_format.rs), which a report reaches as its
bytes.
"""

from __future__ import annotations

from ledare.spec import _reports, measurement_pb2, spec_report_pb2

# The tests that a report's errors can name that are none of the spec's
# methods: "places", that the extracted transistors don't match the drawn
# fingers. The spec test judges such an error whichever methods it selects. No
# check records one now, as the block under test's program fails instead
# (ledare/spec/dut/block_under_test.rs).
CHECKS = ("places",)


def relative_margin(measurement: measurement_pb2.Measurement) -> float | None:
    """`measurement`'s relative margin, or None where it records none, as
    it says (`no_relative_margin`): a quantity's whose limit's unit has no
    true zero, a level's or degC's (decisions/specs.md, "A margin is the
    signed distance from the value to the bound that applies, ..."). One
    unset is 0, as proto3 writes none of 0."""
    if measurement.no_relative_margin:
        return None
    return measurement.relative_margin


def summarize(report: spec_report_pb2.SpecReport) -> None:
    """Fills in `report.expectations` from its measurements, a summary of
    each of their tests and labels, sorted by them, with its worst
    measurement (ledare/spec/order.rs, `worst`), but of a label that they
    record in more than one unit, or as quantities and numbers, or at the
    test's conditions and at groups of them, which it records as its test's
    error instead, once (`unit_problems`), so that no
    worst of them is read. Every summary of a report, a run's, a shard's or
    a merge's (`reading.merge`), passes through that check. The expectation
    core summarizes it (ledare/spec/summaries.rs), and its bytes replace
    the report's, in place: a part of it read before is no longer its
    own."""
    report.ParseFromString(_reports.summarize(report.SerializeToString()))


def unit_problems(report: spec_report_pb2.SpecReport) -> dict[tuple[str, str], str]:
    """Each expectation of `report` whose measurements are in more than one
    unit, or are quantities at some conditions and numbers at others, or
    are of the test's conditions and of groups of them, by its test and
    label, and why that fails it: a label's measurements are in one unit at
    every condition, the unit of the limit that the spec states, all
    quantities or none, and of one kind, so that its worst and the tables
    compare them alike (decisions/specs.md, "A measurement's figures reach
    the core as quantities, ..."). Units are compared as recorded, "" and
    any other apart, as the expectation core finds them
    (ledare/spec/summaries.rs)."""
    return {
        (test, label): why
        for test, label, why in _reports.unit_problems(report.SerializeToString())
    }


def text(report: spec_report_pb2.SpecReport) -> str:
    """`report` in protobuf's text format, as Python's protobuf writes it
    (`text_format.MessageToString`): each field that it holds in the order
    of their numbers, a double as `repr` writes it, a string escaped as
    protobuf escapes one, which says the same for the same report. The
    expectation core writes it (ledare/spec/text_format.rs), so that the
    runner of specs as data writes the same bytes."""
    return _reports.text(report.SerializeToString())
