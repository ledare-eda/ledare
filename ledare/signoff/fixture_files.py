# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The files of a check's fixtures, which a test-only generator of the
check's package writes as a build's action (proposals/done/layout_in_rust.md,
steps 15j and 16j): the cells that the generator's Python draws, as the
checks' tests drew them before their Python was deleted, the circuit and
the PDK's descriptor that they are read with, the PDK's catalogue of
sign-off answers and its models' bins, and the reports that the sign-off
program writes of them, of the cells or of the circuit alone; and the
fixtures of the checks that read the electromigration check's pool, beside
it and that check itself, the files that their programs read and the
reports that each check's own program writes of them; which the checks'
Rust tests, their golden tests and their judging tests read.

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
  file gives it (`signoff.load`), a `HazardAnswers`, unfilled;
- `<pdk>.bins.binpb`: the bins of the PDK's models (`model_bins.load`), a
  `ModelBins`;
- `<pdk>.pdk.binpb`: the PDK's descriptor, a `Pdk`;
- `<pdk>.answers.binpb`: the PDK's catalogue filled from Ledare's estimates
  of what it leaves out, as the action's answers file holds it
  (`measuring.checked_answers`), a `HazardAnswers`.

A fixture of a circuit alone has no cells, nor a report of them. A pool
check's fixture (`PoolFixture`) has the files that its check's program
reads, as its action gives them, and the reports that the programs write of
them:

- `<case>_<pdk>.circuit.binpb` and `<case>_<pdk>.descriptor.binpb`, as a
  drawn fixture's;
- `<case>_<pdk>.readings.binpb`: its readings, a `PoolReadings`, or of
  the hot carrier check, which reads a pool of its own, a
  `HotCarriersReadings`;
- `<case>_<pdk>.signoff_file.binpb`: the PDK's sign-off file, which the
  programs that read it are given (`--signoff`), a `HazardAnswers`: the PDK's own
  (`signoff.file_of`), or the case's;
- `<case>_<pdk>.cells.binpb`: the cells that the layout action drew, which
  the programs that read them are given (`--cells`), a `Library`, of a check
  that reads them, as the high-voltage wells' does (`Program.cells`);
- `<case>_<pdk>.<hazard>_report.binpb`: the report that the program of the
  check of `hazard`, its field of `HazardAnswers`, writes of it, run as the
  check's action runs it, through programs.py (`pool_report`), on the PDK's
  answers file of the pool's programs, as the action is given it, but of
  the electromigration check, whose own answers hold the limits in its
  place (`Program.pool_answers`), and, of a check that reads answers of its
  own, the hot carriers', on the case's (`PoolFixture.answers`) or the
  PDK's answers file of that check.

The command line gives the type of each hazard's reports before the files,
`--message=<hazard>=<type>`, its full name, as check_fixtures.bzl's
`messages` gives it to the golden test that reads them by it: each must be
its program's own (`Program.report`), or nothing is written, so that two
hazards' types swapped fail the build, where a golden of reports that hold
their types' shared fields alone would be written again by them and pass.

Each is written as the program's callers write it, the messages'
`SerializeToString`, the readings deterministically, as a sweep writes
them, each fixture drawn once however many of its files the genrule names.
A file that names no case of the generator, or no part, is refused. It
holds no judging code: a test-only generator is a build's action, whose
program the package's `fixtures_judging_imports_test` holds
(decisions/signoff.md, "No action's program contains a test's
judging code").
"""

from __future__ import annotations

import sys
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import answers_files, model_bins, model_bins_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import programs
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.toolbox.signoff.program import measuring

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
    answers: signoff_pb2.HazardAnswers | None = None
    bins: model_bins_pb2.ModelBins | None = None


@dataclass(frozen=True)
class PoolFixture:
    """A fixture of a check that reads the electromigration check's pool,
    that check's own among them:
    the circuit that its programs read as the layout action drew it, the PDK
    that it is read on, its readings (signoff/readings.proto), as the pool's
    readings action writes them, or, where `deferred`, without their pool's
    part, as a sweep gives a program readings built in process before the
    check reads the pool (pool_program.py), and, of the hot carrier check,
    which reads a pool of its own, its channels' part too
    (`HotCarriersReadings`); the PDK's sign-off file that its programs read
    their hazards' answers of, where not the PDK's own
    (`signoff.file_of`); the target that its programs are given, which
    their words name; the cells that the layout action drew, where its
    check reads them, as the high-voltage wells' does; and the answers
    file of a check that reads answers of its own, where not the PDK's
    (`answers_files.path`): the hot carriers' `SignoffAnswers`, the
    voltage check's, the diode bias's and the electromigration check's
    `DescriptorAnswers`."""

    circuit: circuit_pb2.Package
    pdk: pdk_lib.Pdk
    readings: PoolReadings | HotCarriersReadings
    signoff: signoff_pb2.HazardAnswers | None = None
    deferred: bool = False
    target: str = "//t"
    library: cell_pb2.Library | None = None
    answers: Message | None = None


@dataclass(frozen=True)
class Program:
    """A pool check's program as its action builds it, by its path in the
    generator's runfiles (program.bzl's `exec_program`), whether it
    reads the PDK's sign-off file, whether it
    reads the layout's cells, the set of the answers file of its own
    check's that it reads (`--answers`), by its key in answers.bzl's
    `ANSWERS`, "hot_carriers" or "voltages", where it reads one, the
    parts of its readings that it reads where its check reads them, each
    of which a deferred fixture's readings lack (`--<part>-part=deferred`),
    the type of the report that it writes, its module's `REPORT`, which
    the program's callers read it as, and which `--message` must give its
    hazard (`write`), and whether it reads the answers of the pool's
    programs (`--pool-answers`): the electromigration check's own answers
    hold the limits in their place (pool_program.py's `limits`)."""

    path: str
    signoff: bool
    cells: bool = False
    answers: str | None = None
    parts: tuple[str, ...] = ("pool",)
    report: type[Message] | None = None
    pool_answers: bool = True
    configs: Callable[[PoolFixture], Sequence[bytes | Path]] | None = None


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
            # the case's (commit 958e7da20).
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


def _signoff_file(fixture: PoolFixture) -> signoff_pb2.HazardAnswers:
    if fixture.signoff is not None:
        return fixture.signoff
    return signoff_lib.answers(fixture.pdk)


def _answers(fixture: PoolFixture, answers: str) -> bytes | Path:
    """The answers file of the set `answers` that `fixture` is measured by:
    the case's, or the PDK's as the build writes it."""
    if fixture.answers is not None:
        return fixture.answers.SerializeToString()
    return answers_files.path(fixture.pdk.name, answers)


def _of_kind(readings: Message, hazard: str) -> Message:
    """`readings` of the kind of the check of `hazard`, its key, as the
    readings action writes each check's file and the check's program holds
    it to its own (readings.proto's `PoolReadings.kind`, the hot carrier
    check's `HotCarriersReadings.kind`): a fixture's readings, which serve
    each check whose program reads them alike, the resistor currents' and
    their guideline's, or recorded before readings stated their kind."""
    found = type(readings)()
    found.CopyFrom(readings)
    setattr(found, "kind", hazard)
    return found


def invocation(
    hazard: str, fixture: PoolFixture, program: Program
) -> tuple[list[str], dict[str, bytes | Path]]:
    """The command line and the files that `pool_report` runs `program`,
    the program of the check of `hazard`, with of `fixture`, as its action
    runs it (resistor_currents_report.rs's command line), its readings of
    the check's kind (`_of_kind`), on the PDK's answers file of the pool's
    programs (answers_files.py) where it reads them (`Program.pool_answers`):
    of a fixture whose readings defer their parts, each part that the
    program reads told deferred (`--<part>-part=deferred`,
    `Program.parts`)."""
    arguments = [
        "report",
        *(["--cells={cells}"] if program.cells else []),
        "--circuit={circuit}",
        f"--pdk={_literal(fixture.pdk.name)}",
        "--descriptor={descriptor}",
        f"--block={_literal(fixture.target)}",
        "--readings={readings}",
        *(["--pool-answers={pool_answers}"] if program.pool_answers else []),
        "--report={report}",
    ]
    inputs: dict[str, bytes | Path] = {
        "circuit": fixture.circuit.SerializeToString(),
        "descriptor": fixture.pdk.descriptor.SerializeToString(),
        "readings": _of_kind(fixture.readings, hazard).SerializeToString(
            deterministic=True
        ),
    }
    if program.pool_answers:
        inputs["pool_answers"] = answers_files.path(fixture.pdk.name, "pool")
    if program.signoff:
        arguments.append("--signoff={signoff}")
        inputs["signoff"] = _signoff_file(fixture).SerializeToString()
    if program.cells:
        if fixture.library is None:
            raise ValueError(
                f"the {hazard} check reads cells, which the fixture has none of"
            )
        inputs["cells"] = fixture.library.SerializeToString()
    if program.answers is not None:
        arguments.append("--answers={answers}")
        inputs["answers"] = _answers(fixture, program.answers)
    if program.configs is not None:
        for i, config in enumerate(program.configs(fixture)):
            arguments.append(f"--config={{config_{i}}}")
            inputs[f"config_{i}"] = config
    if fixture.deferred:
        arguments.extend(f"--{part}-part=deferred" for part in program.parts)
    return arguments, inputs


def _deferred_read(
    program: Program, arguments: Sequence[str], inputs: Mapping[str, bytes | Path]
) -> list[str]:
    """The parts of `program.parts` that the program reads of readings that
    defer them: each that it asks for where it alone is told deferred, the
    others read as the readings hold them, whatever reading those raises."""
    told = {f"--{part}-part=deferred" for part in program.parts}
    rest = [argument for argument in arguments if argument not in told]
    found: list[str] = []
    for part in program.parts:
        try:
            programs.run(
                program.path, [*rest, f"--{part}-part=deferred"], inputs, ["report"]
            )
        except programs.ProgramError as error:
            if error.status == DEFERRED:
                found.append(part)
        except Exception:  # noqa: BLE001 - what reading another part raised
            # The program failed past the part, reading another as the
            # readings hold it: it didn't ask for this one.
            pass
    return found


def pool_report(hazard: str, fixture: PoolFixture, program: Program) -> bytes:
    """The report that `program`, the program of the check of `hazard`,
    writes of `fixture`, run as its action runs it (`invocation`), told that
    the readings defer their parts where they do. Raises ValueError where
    the program asks for a part that they defer, as it can't run without
    it, naming each part that it reads so (`_deferred_read`): a fixture
    defers them to hold that its check reads none of them; and what the
    program fails with else, as programs.py raises it."""
    arguments, inputs = invocation(hazard, fixture, program)
    try:
        found = programs.run(program.path, arguments, inputs, ["report"])
    except programs.ProgramError as error:
        if fixture.deferred and error.status == DEFERRED:
            read = _deferred_read(program, arguments, inputs)
            # Where no probe asks for a part (each failed otherwise, as of
            # a file it couldn't write), the part read is unknown: none is
            # named, rather than every part.
            parts = (
                "the " + " and ".join(read) + (" part" if len(read) == 1 else " parts")
                if read
                else "a part, which the probes couldn't tell,"
            )
            raise ValueError(
                f"the {hazard} check reads {parts} of its readings, which "
                "the fixture's readings defer, to hold that it reads none"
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
    if part == "cells":
        if fixture.library is None:
            raise ValueError("a pool check's fixture of no cells has no cells")
        return fixture.library.SerializeToString()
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
    pdk = pdk_testing.load(name)
    if part == "signoff":
        return signoff_lib.answers(pdk).SerializeToString()
    if part == "bins":
        return model_bins.load(pdk).SerializeToString()
    if part == "answers":
        return measuring.checked_answers(pdk).answers.SerializeToString()
    return pdk.descriptor.SerializeToString()


def arguments(argv: Sequence[str]) -> tuple[list[str], dict[str, str]]:
    """The genrule's files and the type of each hazard's reports, of the
    command line's `--message=<hazard>=<type>` and files. Raises ValueError
    for a type not given as that, or a hazard's given twice."""
    outputs: list[str] = []
    messages: dict[str, str] = {}
    for argument in argv:
        if not argument.startswith("--message="):
            outputs.append(argument)
            continue
        hazard, _, message = argument.removeprefix("--message=").partition("=")
        if not hazard or not message or hazard in messages:
            raise ValueError(
                f"a hazard's reports' type must be given once, as "
                f"--message=<hazard>=<type>: {argument}"
            )
        messages[hazard] = message
    return outputs, messages


def _typed(messages: Mapping[str, str], given: Mapping[str, Program]) -> None:
    """Raises ValueError where a hazard's reports' type of `messages` isn't
    its program's of `given`, or names no program."""
    for hazard, message in sorted(messages.items()):
        program = given.get(hazard)
        if program is None:
            raise ValueError(f"--message={hazard}={message}: no program of {hazard}")
        descriptor = program.report.DESCRIPTOR if program.report else None
        own = descriptor.full_name if descriptor is not None else None
        if own != message:
            raise ValueError(
                f"{hazard}'s reports are {own}, its program's, not {message}: "
                "check_fixtures.bzl's `messages` gives the golden test the type "
                "that it reads them as"
            )


def write(
    outputs: Sequence[str],
    cases: Mapping[str, Case],
    given: Mapping[str, Program] | None = None,
    messages: Mapping[str, str] | None = None,
) -> None:
    """Writes each of `outputs`, the genrule's files, of `cases`, the
    reports of pool checks' fixtures by the programs of `given`, by their
    hazards, after holding each type of `messages`, a hazard's reports',
    to its program's (`Program.report`)."""
    _typed(messages or {}, given or {})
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
    hazards, each hazard's of the type that the command line gives it
    (`arguments`)."""
    outputs, messages = arguments(sys.argv[1:])
    write(outputs, cases, pool_programs, messages)
