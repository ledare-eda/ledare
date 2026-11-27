"""The electromigration check of a target, as its report action measures
it (`measure_target`): its Rust program (electromigration_report.rs, of the
crate `signoff_electromigration`'s check.rs), run as a process on the files
that its action reads (signoff/pool_program.py), as a sweep and a test
measure a block with it (proposals/layout_in_rust.md, step 16g); and, of the
same crate through electromigration's extension, the differential pairs at
a block's inputs (`differential_inputs`), what is wrong with what its spec
says of its steered states (`steering_problem`) and how each steered DC
state's pair splits its current (`steered_splits`), which its tests read.
Its test's verdict is report.py's, which no action's program contains."""

from __future__ import annotations

from collections.abc import Mapping
from typing import NamedTuple

from ledare.circuit import circuit_pb2, symmetry
from ledare.layout.cell import Cell
from ledare.layout.fingers import FingerError
from ledare.layout.tech import Tech, TechError
from ledare.pdk import check_estimates, descriptor_answers, planned_estimates
from ledare.requirements import RequirementError
from ledare.signoff import pool, pool_program
from ledare.signoff.electromigration import _network, electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.limits import Limits
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings import Readings

# The program, in the runfiles, as its action builds it.
PROGRAM = "_main/ledare/signoff/electromigration/electromigration_report_program"

# What reading the pool in process raises that the check reports, its
# report's error, as check.py's `measure_target` reported it: a PDK without
# limits, a use without a lifetime or that no limits cover, a layout or a
# circuit that the check can't measure.
REPORTED = (ElectromigrationError, FingerError, RequirementError, TechError)


class DifferentialInput(NamedTuple):
    """A differential pair at a block's inputs: two of its input ports,
    `input` and `image`, mirror images of each other, whose nets reach the
    gates of a source-coupled pair, and that pair's MOSFETs on each, by
    their names in the block's flat netlist, each with the terminal through
    which it carries its side of the tail, its drain."""

    input: str
    image: str
    on_input: tuple[tuple[str, str], ...]
    on_image: tuple[tuple[str, str], ...]


def differential_inputs(package: circuit_pb2.Package) -> list[DifferentialInput]:
    """The differential pairs at the inputs of `package`'s top module: each
    two of its input ports that its symmetric and mirrored pairs map to
    each other (`symmetry.partial`) and whose nets reach the gates of a
    source-coupled pair, the first in name order first. Two mirrored inputs
    that reach only capacitors, as a capacitor DAC's plates, or switches'
    gates, as clocks, aren't one. Raises SymmetryError where the
    schematic's pairs are no symmetry."""
    return [
        DifferentialInput(
            input, image, tuple(map(tuple, on_input)), tuple(map(tuple, on_image))
        )
        for input, image, on_input, on_image in _network.differential_inputs(
            package.SerializeToString(), symmetry.SymmetryError
        )
    ]


def steering_problem(
    readings: Readings, package: circuit_pb2.Package, target: str
) -> str | None:
    """What is wrong with what `target`'s spec says of its steered states,
    as its `readings` give them, given its circuit, `package`: where the
    schematic has a differential pair at its inputs (`differential_inputs`),
    the spec holds each input above the other in a state or an activity
    that it marks `steered`, or says why its use holds neither,
    `no_steering="why"`; it marks no other port, and refuses only where the
    schematic has a pair, so that the refusal can't go stale. Simulates
    nothing."""
    return _network.steering_problem(
        readings.message.SerializeToString(),
        package.SerializeToString(),
        target,
        symmetry.SymmetryError,
    )


def steered_splits(
    readings: Readings,
    package: circuit_pb2.Package,
    currents: Mapping[At, Measured],
) -> list[electromigration_report_pb2.SteeredSplit]:
    """How the pair splits its current at each DC state that the spec
    declares, as its `readings` give them, that holds an input above its
    mirror image: of the current through the drains of the pair's MOSFETs
    (`differential_inputs`), in a block on the axis too, the share through
    those on the input held high, at the condition of `currents` where it
    is the most even, for people."""
    found = _network.steered_splits(
        readings.message.SerializeToString(),
        package.SerializeToString(),
        [
            (
                at.state,
                at.condition,
                None
                if isinstance(measured, Waveforms)
                else [
                    (name, list(device.items())) for name, device in measured.items()
                ],
            )
            for at, measured in currents.items()
        ],
        symmetry.SymmetryError,
    )
    return [
        electromigration_report_pb2.SteeredSplit.FromString(split) for split in found
    ]


def measure_target(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    readings: Readings,
    target: str,
    limits: Limits | None = None,
    in_process: bool = False,
) -> electromigration_report_pb2.ElectromigrationReport:
    """The report that `target`'s check action writes of `cell`, the layout
    of `package`, whose block's spec and pool it reads in `readings`
    (signoff/readings.py), on `tech`'s PDK, or on `limits`', the PDK's
    filled from Ledare's estimates, whose each one it names: its program's,
    run as a process. What kept it from measuring (a PDK without limits, a
    use that states no lifetime, or that no limits cover, a layout or a
    circuit that it can't measure) is its `error`, naming the column above
    the PDK's hottest that the block declines where that leaves the use
    uncovered, but `in_process`, as a sweep reads it, whose error is the
    check's own. Raises what the program failed with, as the Python raised
    it."""
    if limits is None:
        own = check_estimates.Filled(tech.pdk.descriptor.signoff, ())
        taken = planned_estimates.Taken(own, {}, {})
    else:
        taken = planned_estimates.Taken(
            limits.filled, dict(limits.deratings), dict(limits.declined)
        )
    given = pool.Given(
        target,
        tech.pdk if limits is None else limits.pdk,
        package,
        cell,
        readings,
        None,
    )
    return electromigration_report_pb2.ElectromigrationReport.FromString(
        pool_program.run(
            PROGRAM,
            given,
            None,
            REPORTED,
            cells=True,
            answers=descriptor_answers.record(taken).SerializeToString(),
            limits=True,
            in_process=in_process,
        )
    )
