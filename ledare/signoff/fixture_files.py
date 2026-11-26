"""The files of a check's fixtures, which a test-only generator of the
check's package writes as a build's action (proposals/layout_in_rust.md,
step 15j): the cells that the generator's Python draws, as the checks'
tests drew them before their Python was deleted, the circuit and the
PDK's descriptor that they are read with, the PDK's catalogue of sign-off
answers, and the report that the sign-off program writes of them, which
its Rust tests, its golden test and its judging tests read.

A generator is `main(cases)`, its cases by name, each a function of the
PDK's name that draws the fixture (`Fixture`); its genrule names every
file that it writes, `$(OUTS)`, each `<stem>.<part>.binpb`:

- `<case>_<pdk>.cells.binpb`: the fixture's cells, a `Library`;
- `<case>_<pdk>.circuit.binpb`: its circuit, a `Package`;
- `<case>_<pdk>.descriptor.binpb`: the descriptor of the PDK that it is
  drawn and read on, a `Pdk`, its rules changed where the case changes them;
- `<case>_<pdk>.report.binpb`: the report that the sign-off program writes
  of it (`measuring.measure`), by the case's answers or the PDK's own;
- `<pdk>.signoff.binpb`: the PDK's catalogue of sign-off answers as its
  file gives it (`signoff.load`), a `Signoff`, unfilled.

Each is written as the program's callers write it, the messages'
`SerializeToString`, each fixture drawn once however many of its files the
genrule names. A file that names no case of the generator, or no part, is
refused. It holds no judging code: a test-only generator is a build's
action, whose program the package's `fixtures_judging_imports_test` holds
(decisions/verification.md, "No action's program contains a test's
judging code").
"""

from __future__ import annotations

import sys
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.signoff import measuring


@dataclass(frozen=True)
class Fixture:
    """A fixture's cells, its circuit, the PDK that it is drawn and read on,
    and the answers that its report is written by, where not the PDK's
    whole catalogue with Ledare's estimates (`measuring.measure`)."""

    library: cell_pb2.Library
    circuit: circuit_pb2.Package
    pdk: pdk_lib.Pdk
    answers: signoff_pb2.Signoff | None = None


Case = Callable[[str], Fixture]


def _written(part: str, fixture: Fixture) -> bytes:
    if part == "cells":
        return fixture.library.SerializeToString()
    if part == "circuit":
        return fixture.circuit.SerializeToString()
    if part == "descriptor":
        return fixture.pdk.descriptor.SerializeToString()
    if part == "report":
        found = measuring.measure(
            fixture.library, fixture.circuit, fixture.pdk, fixture.answers
        )
        return found.SerializeToString()
    raise ValueError(f"no fixture's file is a {part}")


def write(outputs: Sequence[str], cases: Mapping[str, Case]) -> None:
    """Writes each of `outputs`, the genrule's files, of `cases`."""
    drawn: dict[tuple[str, str], Fixture] = {}
    for output in outputs:
        path = Path(output)
        stem, _, part = path.name.removesuffix(".binpb").rpartition(".")
        if not path.name.endswith(".binpb") or not stem:
            raise ValueError(f"{output} isn't <stem>.<part>.binpb")
        if part == "signoff":
            catalogue = signoff_lib.load(pdk_lib.load(stem))
            path.write_bytes(catalogue.SerializeToString())
            continue
        case, _, pdk = stem.rpartition("_")
        if case not in cases:
            raise ValueError(f"{output} names no case: {', '.join(sorted(cases))}")
        if (case, pdk) not in drawn:
            drawn[case, pdk] = cases[case](pdk)
        path.write_bytes(_written(part, drawn[case, pdk]))


def main(cases: Mapping[str, Case]) -> None:
    """Writes the files that the command line names, of `cases`."""
    write(sys.argv[1:], cases)
