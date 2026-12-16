# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The symmetry check's program as a sweep and a test measure a block with
it: `symmetry_report`, the check's report of an extraction's typed result,
which its Rust program (symmetry_report.rs), the program of a block's
`:<block>_<pdk>_symmetry_report` action, writes, run as a process on the
files that its action reads (ledare/signoff/programs.py,
proposals/layout_in_rust.md, Decided 18); and `report_of`, of a circuit
and readings as the action's files hold them. Its test,
`:<block>_<pdk>_symmetry`, is ledare/signoff/reading.py's `symmetry`, whose
verdict the program doesn't contain.

A sweep reads the readings that its block's pool writes, its calibration
planned, simulated and read in process by the Rust programs that the
pool's actions run (ledare/signoff/local_pool.py's `symmetry`), and gives
them to `report_of`, as the report's action gives its program the pool's
file.

A test that holds the comparison to an operating point and units of its
own builds the readings in process instead (symmetry_readings.py's
`in_process`), and answers the spreads as the matched groups' comparison
asks for them. The
program asks them: it runs on the readings and the answers so far
(calibration_asked.proto), and where the comparison asks past them, it
stops, writes that request and exits 3. It is answered here, one call,
and the program runs again with it, until it writes the report: a run for
each request, some 10 ms each. So each request is asked where the
comparison asks it, in its order, and no other; no call is made before
the comparison asks for it, after the pairs' comparison and every refusal
before it; and what a call raises is raised as it was, the error itself.

The callables' contract: a call answers its request and changes nothing
of what the comparison reads, the operating point's currents and voltages
among them, which the program read before the call, in another process."""

from __future__ import annotations

import os
import tempfile
from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import programs
from ledare.signoff.symmetry import (
    calibration_asked_pb2,
    mirror,
    symmetry_readings_pb2,
    symmetry_report_pb2,
)
from ledare.signoff.symmetry.symmetry_readings import (
    Calibration,
    Units,
    calibration_part,
    in_process,
)
from ledare.spec.spec import Spec

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path("ledare/signoff/symmetry/symmetry_report_program")

# The program's exit status where it asks for more of the calibration
# (signoff/pool_program.rs's `DEFERRED`).
ASKED = 3

Asked = calibration_asked_pb2.CalibrationAsked


def _literal(words: str) -> str:
    """`words` as a literal of a template that `str.format` formats, as
    programs.py formats the program's arguments."""
    return words.replace("{", "{{").replace("}", "}}")


def _run(
    pdk: pdk_lib.Pdk,
    circuit: circuit_pb2.Package | Path,
    readings: bytes | Path,
    calibration: Asked | None = None,
    extraction: bytes | Path | None = None,
    cells: bytes | Path | None = None,
) -> symmetry_report_pb2.SymmetryReport | Asked:
    """The report that the program writes, or, given `calibration`, the
    answers so far of a calibration asked in process, what it asks past
    them; given `extraction`, the extraction's typed result or its file,
    of its passives' sizes (`--extraction`), and given `cells`, the layout's
    cells that it was extracted from or their file (`--cells`)."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        asked = Path(directory) / "asked.binpb"
        extra: list[str] = []
        inputs: dict[str, bytes | Path] = {
            "circuit": circuit
            if isinstance(circuit, Path)
            else circuit.SerializeToString(),
            "descriptor": pdk.descriptor.SerializeToString(),
            "readings": readings,
        }
        if extraction is not None:
            extra.append("--extraction={extraction}")
            inputs["extraction"] = extraction
        if cells is not None:
            extra.append("--cells={cells}")
            inputs["cells"] = cells
        if calibration is not None:
            extra += ["--calibration={calibration}", "--asked={asked}"]
            inputs["calibration"] = calibration.SerializeToString()
            # A path of the caller's, which the program writes and which is
            # read after it exits 3, when `run` gives no outputs.
            inputs["asked"] = asked
        try:
            found = programs.run(
                PROGRAM,
                [
                    "report",
                    "--circuit={circuit}",
                    f"--pdk={_literal(pdk.name)}",
                    "--descriptor={descriptor}",
                    "--readings={readings}",
                    "--report={report}",
                    *extra,
                ],
                inputs,
                ["report"],
            )
        except programs.ProgramError as error:
            if calibration is None or error.status != ASKED:
                raise
            return Asked.FromString(asked.read_bytes())
    return symmetry_report_pb2.SymmetryReport.FromString(found["report"])


def report_of(
    pdk: pdk_lib.Pdk,
    circuit: circuit_pb2.Package | Path,
    readings: bytes | Path,
    extraction: bytes | Path | None = None,
    cells: bytes | Path | None = None,
) -> symmetry_report_pb2.SymmetryReport:
    """The report that the action's program writes of `circuit`, the
    layout's circuit or its file, on `pdk`, `readings`, the check's
    readings' bytes or their file (symmetry_readings.proto),
    `extraction`, the extraction's typed result's bytes or its file, whose
    passives' sizes the drops attribute currents by (`--extraction`), and
    `cells`, the bytes or the file of the layout's cells that it was
    extracted from (`--cells`), as the action gives them; without what the
    block lists, which its test reads. Without `extraction`, as of readings
    of a netlist of text, parallel passives that the drops need the sizes of
    are refused. The program reads and checks `cells`, where given, which tell
    the cards of passives in parallel apart where a group's drops read them;
    without them, such drops are unchecked."""
    found = _run(pdk, circuit, readings, None, extraction, cells)
    assert isinstance(found, symmetry_report_pb2.SymmetryReport)
    return found


def symmetry_report(
    pdk: pdk_lib.Pdk,
    extraction: extraction_pb2.Extraction,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    spec_class: type[Spec] | None,
    units: Units | None = None,
    cells: bytes | Path | None = None,
) -> symmetry_report_pb2.SymmetryReport:
    """The report of `extraction`, the typed result of the extraction of
    `schematic`'s top module's layout on `pdk`, its passives' sizes its own,
    and of `cells`, the layout's cells that it was extracted from, where
    they are given (`report_of`), at `operating`, the operating point, its
    passive units' spreads `units`, as a test measures it: of its readings built in
    process (symmetry_readings.py's `in_process`), `spec_class` the block's
    spec's class (None for a block without one), the spreads that the
    comparison asks for asked of `operating` and `units`, one call for each
    request, in its order. Refuses the symmetry intents before it reads the
    netlist, as the readings' program does (read.rs)."""
    readings = _readings(extraction, schematic, operating, spec_class)
    sizes = extraction.SerializeToString()
    if operating is None and units is None:
        return report_of(pdk, schematic, readings, sizes, cells)
    found, _ = _asked(pdk, schematic, readings, operating, units, sizes, cells)
    return found


def _readings(
    extraction: extraction_pb2.Extraction,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None,
    spec_class: type[Spec] | None,
) -> bytes:
    """`symmetry_report`'s readings, as the program reads them: the netlist
    of `extraction`, after the symmetry intents' refusal, what the spec
    declares, and the operating point's currents and voltages, where there
    is one, the spreads to be asked."""
    mirror.symmetric(schematic)
    readings = in_process(extraction, spec_class, operating, None).message
    if operating is not None:
        calibration_part(
            Calibration(True, operating.currents, operating.voltages, {}, {}),
            readings,
        )
    return readings.SerializeToString()


def _asked(
    pdk: pdk_lib.Pdk,
    schematic: circuit_pb2.Package,
    readings: bytes,
    operating: mirror.OperatingPoint | None,
    units: Units | None,
    extraction: bytes | Path | None = None,
    cells: bytes | Path | None = None,
) -> tuple[symmetry_report_pb2.SymmetryReport, Asked]:
    """The report of `readings`, its passives' sizes `extraction`'s and its
    drawn units `cells`', where they are given, its calibration asked of
    `operating` and `units`, request by request, each run of the program
    given the same files, and the answers that it took."""
    answers = Asked(units=units is not None)
    while True:
        found = _run(pdk, schematic, readings, answers, extraction, cells)
        if isinstance(found, symmetry_report_pb2.SymmetryReport):
            return found, answers
        if len(found.requests) != 1:
            raise programs.ProgramError(
                f"{PROGRAM} asked for {len(found.requests)} requests of the "
                "calibration, not one",
                ASKED,
            )
        # Outside the program's handling: a simulation's error is raised
        # as itself, its cause and context its own.
        answers.requests.append(_answer(found.requests[0], operating, units))


def _answer(
    request: Asked.Request,
    operating: mirror.OperatingPoint | None,
    units: Units | None,
) -> Asked.Request:
    """`request` answered, by a call of `operating`'s `unit_sigma` or of
    `units`, as the comparison called them, of the unit or device that the
    program encoded, which decodes to the comparison's."""
    if request.HasField("sigma"):
        assert operating is not None, "the program asks no spread without one"
        asked = request.sigma
        sigma = operating.unit_sigma(
            circuit_pb2.Mosfet.FromString(asked.unit), asked.amperes
        )
        return Asked.Request(
            sigma=symmetry_readings_pb2.SymmetryReadings.Sigma(
                unit=asked.unit, amperes=asked.amperes, sigma=sigma
            )
        )
    assert units is not None, "the program asks no unit without them"
    device = request.unit.device
    passive = units(circuit_pb2.Device.FromString(device))
    return Asked.Request(
        unit=symmetry_readings_pb2.SymmetryReadings.Unit(
            device=device,
            spread=passive.spread,
            value=passive.value,
            resting=passive.resting,
        )
    )
