"""The hazards of a PDK's catalogue (`Signoff` in
ic/ledare/pdk/signoff.proto),
found by reflection, not by a list of names, so that a hazard added to the
catalogue reaches every reader at once, each with the PDK's answer, from
its whole catalogue, the descriptor's answers with the sign-off file's
(`signoff.load`). A library of its own, so that the checks'
report (report.py), which an action's program loads, and the catalogue's
judging (catalogue.py), which no action's program may contain, both read
the hazards one way."""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any

from ic.ledare.pdk import signoff_pb2


def hazards(answers: signoff_pb2.Signoff) -> Iterator[tuple[str, Any]]:
    """Each hazard of the catalogue, by its field's name, in the
    catalogue's order, with its answer in `answers`, a PDK's whole
    catalogue (`signoff.load`), its message, or None where `answers` leaves
    it unset. A hazard is a field whose message has an `answer`, so that
    `left_out`, what the checks leave out, `matching`, the matching test's
    figures, and `package_guidelines`, the package's guideline IDs that
    Ledare's checks judge, which are none, aren't."""
    catalogue = signoff_pb2.Signoff.DESCRIPTOR
    assert catalogue is not None
    for field in catalogue.fields:
        message = field.message_type
        if message is None or "answer" not in message.oneofs_by_name:
            continue
        name = field.name
        yield name, getattr(answers, name) if answers.HasField(name) else None
