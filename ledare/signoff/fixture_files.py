"""The files of a check's fixtures, which a test-only generator of the
check's package writes as a build's action (proposals/layout_in_rust.md,
steps 15j and 16j): the cells that the generator's Python draws, as the
checks' tests drew them before their Python was deleted, the circuit and
the PDK's descriptor that they are read with, the PDK's catalogue of
sign-off answers and its models' bins, and the reports that the sign-off
program writes of them, of the cells or of the circuit alone; and the
fixtures of the checks that read the electromigration check's pool beside
it, the files that their programs read and the reports that each check's
own program writes of them; which the checks' Rust tests, their golden
tests and their judging tests read.

A generator is `main(cases, pool_programs)`, its cases by name, each a
function of the PDK's name that draws the fixture (`Fixture`) or makes a
pool check's (`PoolFixture`), and the programs of the pool checks whose
reports it writes, by their hazards (`Program`), in its runfiles; its
genrule names every file that it writes, `$(OUTS)`, each
`<stem>.<part>.binpb`:

- `<case>_<pdk>.cells.binpb`: the fixture's cells, a `Library`;
- `<case>_<pdk>.circuit.binpb`: its circuit, a `Package`;
- `<case>_<pdk>.descriptor.binpb`: the descriptor of the PDK that it is
  drawn and read on, a `Pdk`, its rules changed where the case changes them;
- `<case>_<pdk>.report.binpb`: the report that the sign-off program writes
  of it (`measuring.measure`), by the case's answers or the PDK's own, and
  its bins or the PDK's models';
- `<case>_<pdk>.circuit_report.binpb`: the report that the program writes
  of its circuit alone (`measuring.measure_circuit`), by the case's answers
  or the PDK's own, and the PDK's models' bins, which `measure_circuit`
  holds a transistor to: of a case that gives bins of its own, refused;
- `<pdk>.signoff.binpb`: the PDK's catalogue of sign-off answers as its
  file gives it (`signoff.load`), a `Signoff`, unfilled;
- `<pdk>.bins.binpb`: the bins of the PDK's models (`model_bins.load`), a
  `ModelBins`;
- `<pdk>.pdk.binpb`: the PDK's descriptor, a `Pdk`;
- `<pdk>.answers.binpb`: the PDK's catalogue filled from Ledare's estimates
  of what it leaves out, as the action's answers file holds it
  (`measuring.checked_answers`), a `Signoff`.

A fixture of a circuit alone has no cells, nor a report of them. A pool
check's fixture (`PoolFixture`) has the files that its check's program
reads, as its action gives them, and the reports that the programs write of
them:

- `<case>_<pdk>.circuit.binpb` and `<case>_<pdk>.descriptor.binpb`, as a
  drawn fixture's;
- `<case>_<pdk>.readings.binpb`: its readings, a `PoolReadings`;
- `<case>_<pdk>.signoff_file.binpb`: the PDK's sign-off file, which the
  programs that read it are given (`--signoff`), a `Signoff`: the PDK's own
  (`signoff.file_of`), or the case's;
- `<case>_<pdk>.<hazard>_report.binpb`: the report that the program of the
  check of `hazard`, its field of `Signoff`, writes of it, run as the
  check's action runs it, through programs.py (`pool_report`), on the PDK's
  answers file of the pool's programs, as the action is given it.

Each is written as the program's callers write it, the messages'
`SerializeToString`, the readings deterministically, as a sweep writes
them, each fixture drawn once however many of its files the genrule names.
A file that names no case of the generator, or no part, is refused. It
holds no judging code: a test-only generator is a build's action, whose
program the package's `fixtures_judging_imports_test` holds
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
from ledare.pdk import answers_files, model_bins, model_bins_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import measuring, programs
from ledare.signoff.readings_pb2 import PoolReadings

# The status that a pool check's program exits with where its check reads
# the pool's part that it isn't given (pool_program.py's `DEFERRED`, a
# module of the sweep's, which reads the pool in process, as no generator
# does).
DEFERRED = 3


@dataclass(frozen=True)
class Fixture:
    """A fixture's cells, None of a circuit alone, its circuit, the PDK that
    it is drawn and read on, the answers that its reports are written by,
    where not the PDK's whole catalogue with Ledare's estimates
    (`measuring.measure`), and the bins that its report of its cells holds a
    transistor to, where not the PDK's models'."""

    library: cell_pb2.Library | None
    circuit: circuit_pb2.Package
    pdk: pdk_lib.Pdk
    answers: signoff_pb2.Signoff | None = None
    bins: model_bins_pb2.ModelBins | None = None


@dataclass(frozen=True)
class PoolFixture:
    """A fixture of a check that reads the electromigration check's pool:
    the circuit that its programs read as the layout action drew it, the PDK
    that it is read on, its readings (signoff/readings.proto), as the pool's
    readings action writes them, or, where `deferred`, without their pool's
    part, as a sweep gives a program readings built in process before the
    check reads the pool (pool_program.py); the PDK's sign-off file that
    its programs read their hazards' answers of, where not the PDK's own
    (`signoff.file_of`); and the target that its programs are given, which
    their words name."""

    circuit: circuit_pb2.Package
    pdk: pdk_lib.Pdk
    readings: PoolReadings
    signoff: signoff_pb2.Signoff | None = None
    deferred: bool = False
    target: str = "//t"


@dataclass(frozen=True)
class Program:
    """A pool check's program as its action builds it, by its path in the
    generator's runfiles ("_main/<package>/<name>", program.bzl's
    `exec_program`), and whether it reads the PDK's sign-off file."""

    path: str
    signoff: bool


Case = Callable[[str], Fixture | PoolFixture]


def _written(part: str, fixture: Fixture) -> bytes:
    if part in ("cells", "report") and fixture.library is None:
        raise ValueError(f"a fixture of a circuit alone has no {part}")
    if part == "cells":
        assert fixture.library is not None
        return fixture.library.SerializeToString()
    if part == "circuit":
        return fixture.circuit.SerializeToString()
    if part == "descriptor":
        return fixture.pdk.descriptor.SerializeToString()
    if part == "report":
        assert fixture.library is not None
        found = measuring.measure(
            fixture.library,
            fixture.circuit,
            fixture.pdk,
            fixture.answers,
            bins=fixture.bins,
        )
        return found.SerializeToString()
    if part == "circuit_report":
        if fixture.bins is not None:
            # The circuit's report would hold the PDK's models' bins, not
            # the case's (!1303's review).
            raise ValueError(
                "a circuit's report holds the PDK's models' bins: "
                "a case of bins of its own has none"
            )
        found = measuring.measure_circuit(fixture.circuit, fixture.pdk, fixture.answers)
        return found.SerializeToString()
    raise ValueError(f"no fixture's file is a {part}")


def _literal(words: str) -> str:
    """`words` as a literal of a template that `str.format` formats, as
    programs.py's `run` formats each argument."""
    return words.replace("{", "{{").replace("}", "}}")


def _signoff_file(fixture: PoolFixture) -> signoff_pb2.Signoff:
    if fixture.signoff is not None:
        return fixture.signoff
    return signoff_lib.file_of(fixture.pdk)


def pool_report(hazard: str, fixture: PoolFixture, program: Program) -> bytes:
    """The report that `program`, the program of the check of `hazard`,
    writes of `fixture`, run as its action runs it
    (resistor_currents_report.rs's command line), on the PDK's answers file
    of the pool's programs (answers_files.py), told that the readings defer
    their pool's part where they do. Raises ValueError where the program
    asks for that part, as it can't run without it: a fixture defers it to
    hold that its check reads nothing of the pool; and what the program
    fails with else, as programs.py raises it."""
    arguments = [
        "report",
        "--circuit={circuit}",
        f"--pdk={_literal(fixture.pdk.name)}",
        "--descriptor={descriptor}",
        f"--block={_literal(fixture.target)}",
        "--readings={readings}",
        "--pool-answers={pool_answers}",
        "--report={report}",
    ]
    inputs: dict[str, bytes | Path] = {
        "circuit": fixture.circuit.SerializeToString(),
        "descriptor": fixture.pdk.descriptor.SerializeToString(),
        "readings": fixture.readings.SerializeToString(deterministic=True),
        "pool_answers": answers_files.path(fixture.pdk.name, "pool"),
    }
    if program.signoff:
        arguments.append("--signoff={signoff}")
        inputs["signoff"] = _signoff_file(fixture).SerializeToString()
    if fixture.deferred:
        arguments.append("--pool-part=deferred")
    try:
        found = programs.run(program.path, arguments, inputs, ["report"])
    except programs.ProgramError as error:
        if fixture.deferred and error.status == DEFERRED:
            raise ValueError(
                f"the {hazard} check reads the pool, which the fixture's "
                "readings defer, to hold that it reads none"
            ) from error
        raise
    return found["report"]


def _pool_written(
    part: str, fixture: PoolFixture, given: Mapping[str, Program]
) -> bytes:
    if part == "circuit":
        return fixture.circuit.SerializeToString()
    if part == "descriptor":
        return fixture.pdk.descriptor.SerializeToString()
    if part == "readings":
        return fixture.readings.SerializeToString(deterministic=True)
    if part == "signoff_file":
        return _signoff_file(fixture).SerializeToString()
    hazard = part.removesuffix("_report")
    if hazard != part and hazard in given:
        return pool_report(hazard, fixture, given[hazard])
    raise ValueError(
        f"no pool check's fixture's file is a {part}: its reports are of "
        f"{', '.join(f'{h}_report' for h in sorted(given)) or 'no program'}"
    )


def _pdk_written(part: str, name: str) -> bytes:
    """The PDK `name`'s file `part`: its catalogue, its models' bins, its
    descriptor, or its catalogue filled from Ledare's estimates."""
    pdk = pdk_lib.load(name)
    if part == "signoff":
        return signoff_lib.load(pdk).SerializeToString()
    if part == "bins":
        return model_bins.load(pdk.name).SerializeToString()
    if part == "answers":
        return measuring.checked_answers(pdk).answers.SerializeToString()
    return pdk.descriptor.SerializeToString()


def write(
    outputs: Sequence[str],
    cases: Mapping[str, Case],
    given: Mapping[str, Program] | None = None,
) -> None:
    """Writes each of `outputs`, the genrule's files, of `cases`, the
    reports of pool checks' fixtures by the programs of `given`, by their
    hazards."""
    drawn: dict[tuple[str, str], Fixture | PoolFixture] = {}
    for output in outputs:
        path = Path(output)
        stem, _, part = path.name.removesuffix(".binpb").rpartition(".")
        if not path.name.endswith(".binpb") or not stem:
            raise ValueError(f"{output} isn't <stem>.<part>.binpb")
        if part in ("signoff", "bins", "pdk", "answers"):
            path.write_bytes(_pdk_written(part, stem))
            continue
        case, _, pdk = stem.rpartition("_")
        if case not in cases:
            raise ValueError(f"{output} names no case: {', '.join(sorted(cases))}")
        if (case, pdk) not in drawn:
            drawn[case, pdk] = cases[case](pdk)
        fixture = drawn[case, pdk]
        if isinstance(fixture, PoolFixture):
            path.write_bytes(_pool_written(part, fixture, given or {}))
        else:
            path.write_bytes(_written(part, fixture))


def main(
    cases: Mapping[str, Case], pool_programs: Mapping[str, Program] | None = None
) -> None:
    """Writes the files that the command line names, of `cases`, the
    reports of pool checks' fixtures by `pool_programs`, by their
    hazards."""
    write(sys.argv[1:], cases, pool_programs)
