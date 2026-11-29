# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The hazards of a PDK's catalogue (`Signoff` in
ledare/pdk/signoff.proto),
found from the catalogue's descriptor by the crate `signoff_hazards`
(hazards.rs, through `ledare.signoff._hazards`), not by a list of names, so
that a hazard added to the catalogue reaches every reader at once, Rust's
and Python's, each with the PDK's answer, from its whole catalogue, the
descriptor's answers with the sign-off file's (`signoff.load`). A library
of its own, with an extension of its own, so that the catalogue's judging
(catalogue.py) and the tests' (report_goldens.py, conformance_test.py)
read the hazards as the sign-off program does, and load no other code of
sign-off's."""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any

from ledare.pdk import signoff_pb2
from ledare.signoff import _hazards


def hazards(answers: signoff_pb2.Signoff) -> Iterator[tuple[str, Any]]:
    """Each hazard of the catalogue, by its field's name, in the
    catalogue's order, with its answer in `answers`, a PDK's whole
    catalogue (`signoff.load`), its message, or None where `answers` leaves
    it unset. A hazard is a field whose message has an `answer`, so that
    `left_out`, what the checks leave out, `matching`, the matching test's
    figures, and `package_guidelines`, the package's guideline IDs that
    Ledare's checks judge, which are none, aren't."""
    for name in _hazards.hazards():
        yield name, getattr(answers, name) if answers.HasField(name) else None
